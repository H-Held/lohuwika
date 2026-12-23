# 321 - Bug: a run with any library part keeps all rows in RAM; `--record checks` misses a net at ground

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/321-library-parts-never-stream
- Merge into: dev
- Needs: none
- Related: 267, 314
- Decision: none
- Version impact: Z

## Goal

(a) `record_cmd::streams` asks `simulation.power.is_empty()`, but every library part has an entry there, also without `[power]`.
So every run with a library part keeps all rows in RAM, while `docs/api/table-file.md` says this only of parts with `[power]`. (b)
`--record checks` with a `.meas` on a net that a part shorts to ground writes no column for it; the measured value is right.

## Requirements

- R1: A run whose library parts have no `[power]` streams as a run without library parts, with the same bytes in the result.
- R2: Parts with `[power]` behave as before.
- R3: `--record checks` has a column for every signal of the measurements, 0 for a net at ground.

## Edge cases and errors

- `--ratings`, part limits, `.meas`, `.fft`, `--thin`, `--format bin` with a library part: same results as before.
- A result that does not stream for another reason stays as it is.

## Affected areas

- `crates/lohuwika-cli/src/record_cmd.rs`, `docs/api/table-file.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: 
