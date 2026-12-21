# 190 - suite50 tool: `case` gives exit 2 for a CSV error, a NaN error names the other file

- Status: in-progress
- Difficulty: easy (developer tool)
- Task: none
- Requested by: cleanup 184 (review)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/190-suite50-tool-exit-and-file-names
- Merge into: dev
- Needs: none
- Related: 176, 184
- Decision: none
- Version impact: none (developer tool)

## Goal

The suite50 tool should report a CSV that cannot be compared the same way in every command,
and name the file that holds the bad value.

## Findings

- 2026-12-18, cleanup 184 (review of 176): `one_case` turns `CsvError` into a run error
  (`.map_err(|e| e.0)`), so `case` ends with exit 2 where `compare` and `accuracy` give exit 1
  (README: exit 1).
- `compare t.csv r.csv` with the row `1,NaN` in `t.csv` says `r.csv: value not finite at t = 1`:
  `one_way(reference, test)` runs first and names its `points` file.

## Requirements

- R1: `case` with a CSV that cannot be compared ends with exit 1, as `compare` and `accuracy`.
- R2: The "value not finite" error names the file that holds the value.

## Edge cases and errors

- Both files bad: the first one read is named.

## Affected areas

- `scripts/bench/suite50/tool/src/`, `scripts/bench/suite50/README.md`.

## Out of scope

- The engine.

## Decisions and assumptions

- none
