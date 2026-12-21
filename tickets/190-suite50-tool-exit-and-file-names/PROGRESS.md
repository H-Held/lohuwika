# 190 - Progress

Updated: 2026-12-21 07:55 UTC

## State

Started. Read code: `case` catches every `one_case` error, prints `FAIL`, ends with exit 1.
So a CSV error in `case` already ends with exit 1 today; a run error in `case` also ends with
exit 1 (README: exit 2). Cause: `one_case` returns `String`, CSV and run errors look the same.

## Next step

- `one_case` returns `Failure`; `case` keeps going per netlist, ends exit 2 if a run failed,
  else exit 1 on CSV error or failed check.
- `one_way`: "value not finite" names the file that holds the value.
- Tests: fake baseline script (unix) for `case`; NaN test in `compare.rs`.

## Decisions and assumptions

- 2026-12-21: R1 read as "CSV error and run error kept apart in `case`", as README says (exit 1
  CSV, exit 2 run). Reason: CSV error already gave exit 1 via the `FAIL` loop; the real gap is
  the lost distinction.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems

None.
