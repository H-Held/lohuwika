# 285 - Summary

- Result: a `.dc` sweep that stops at a later point first prints the E1470 lines (`--ratings warn`: W1470) of the points before,
  then the error of the point that failed. Exit code 1. The report files hold both.
  Docs: [dc-sweep.md](../../../docs/api/dc-sweep.md#output).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/285-dc-failed-sweep-hides-errors/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the lines of the failed point are kept until the sweep ends | the ticket wants the earlier points first |
| 2026-12-23 | the errors are printed before the CSV is written, as before | a CSV that cannot be written then does not hide them |
| 2026-12-23 | R2: only curves with `extrapolation = "error"` are concerned | `.dc` checks no other limits or ratings |
| 2026-12-23 | no `.meas` of a stopped sweep | as before, not part of the ticket |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli -- --skip speed_medium --skip speed_slow` | 1151 passed; 0 failed |
| `--test loads --test dc_sweep` with `src/` as before the fix | `dc_sweep_that_stops_tells_the_errors_of_the_points_before` fails, the others pass |
| example of the ticket with the program | E1470 with `6 V above max 4 V, first at v = 5`, then `r9: resistor must be positive finite`, exit 1 |
| clippy, whole workspace, and `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2763 passed 0 failed 17 ignored (batch of 283 284 285) |

## Eval

- C1: passed.
- C2: passed, one line, text as before.

## Test changes

None.

## Not verified, open points

- Not run on Windows.
- A CSV that cannot be written still leaves only its own error in the report files, not the ones before (as before).
