# 294 - Bug: library files accept `nan`, `inf` and `1e999` as values

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/294-library-values-nan-inf
- Merge into: dev
- Needs: none
- Related: 012, 289
- Decision: none
- Version impact: Z

## Goal

`[[limits]]` with `max = nan` passes the check, and the limit never triggers: no E1470, exit code 0; with `max = "0.5 V"` it is
E1470, exit code 3. `default = nan` or `1e999` in a curve file passes the check, then the run stops with "MNA has NaN or infinite
coefficients".

## Requirements

- R1: Every number of a library file that must be finite is refused with file and line when it is `nan`, infinite or too large: parameters, limits, ratings, curves, tests, units with a prefix.
- R2: Where infinity has a documented meaning, it still works.

## Edge cases and errors

- `"1e308 kV"`: too large only after the prefix.
- Measurement and stimulus files.

## Affected areas

- `crates/lohuwika-libformat/src/units.rs`, `csv.rs`, `part/checker.rs` `value`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by cleanup 289, shown by a run.
