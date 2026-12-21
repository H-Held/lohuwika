# 185 - `--thin`: tolerance without the absolute 1e-6 of the documentation

- Status: in-progress
- Difficulty: easy (one formula, tests)
- Task: none
- Requested by: cleanup 184 (review)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/185-thin-absolute-floor
- Merge into: dev
- Needs: none
- Related: 165, 184
- Decision: none
- Version impact: Z

## Goal

`run --thin <e>` should drop rows within `e` x largest magnitude of the column + 1e-6, as
`docs/api/table-file.md`, the help text and 165 rd.md say. The code leaves out the 1e-6.

## Findings

- 2026-12-18, cleanup 184, read and tried on `3472733`: `table_file.rs` builds the
  tolerance as `e * t` (`Thinner::new(top.iter().map(|t| e * t)...)`). A column of all zeros
  gets tolerance 0; a column with 1 nA peak and 1e-10 ripple keeps every ripple row.
- Tried in a unit test (184): 3000 rows on one straight line with tolerance 0 keep 7 rows
  (rounding of the line, about 1e-13) instead of 4.

## Requirements

- R1: Tolerance of column `j` is `e * max|x_j| + 1e-6` (values in V or A), as documented.
- R2: CSV of a run without `--thin` unchanged (byte-identical to `dev`).

## Edge cases and errors

- Column of all zeros: every row of it lies within 1e-6; rows are kept only for other columns.
- NaN values: still kept (test `thinning_keeps_nan_values_and_equal_times`).

## Affected areas

- `crates/lohuwika-cli/src/table_file.rs`: tolerance; tests there and in `tests/compact_results.rs`.

## Out of scope

- The thinning method itself, `THIN_WINDOW`, the help text (already says + 1e-6).

## Decisions and assumptions

- none
