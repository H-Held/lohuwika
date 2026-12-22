# 248 - Summary

- Result: review of 169, 170, 087, 088, 089, 220, 068, 224, 035, 160. 8 findings: 5 fixed, 3 kept.
  1 bug: new ticket 249. Report:
  [docs/reviews](../../../docs/reviews/2026-12-22-248-cleanup.md)
- Merged into: dev
- Version impact: patch (faster, same results)
- Last complete progress: commit `abc596e`, `tickets/248-cleanup/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | Division by zero is searched only in expressions with a division | all others cannot have one |
| 2026-12-22 | `Outcome::error` stays | an own field for the code changes the public API |

## Tests

| Command | Result (summary line) |
|---|---|
| outputs before and after: 180 `layout crossings`, 16 `layout dc`, 14 `trace --html`, 168 `run` with `.meas` | byte-identical |
| `trace_cli`, `layout_cli`, `measure`, `record_none` | `19 passed`, `10 passed`, `25 passed`, `14 passed` |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 1943 passed 0 failed 16 ignored |

Benchmarks: in the report.

## Test changes

None: no test merged or removed, no expected value, limit or skip changed.

## Not verified, open points

- Review by the author of the tickets, no independent one.
- Skipped files, for the next cleanup: cli `src/cache.rs`, `tests/cache.rs`, `src/table_file.rs`
  (226, 227).
