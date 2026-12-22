# 247 - Summary

- Result: review of 214, 215, 069, 228, 090, 093, 075. 6 findings: 3 fixed, 2 kept, 1 skipped
  (locked file), no bug. Report: [docs/reviews](../../../docs/reviews/2026-12-22-247-cleanup.md)
- Merged into: dev
- Version impact: none
- Last complete progress: commit `daf9f3d`, `tickets/247-cleanup/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | No benchmark | changed code runs once per call, less than a millisecond |
| 2026-12-22 | Files of locked tickets reviewed, not changed | WORKFLOW.md, "Cleanup ticket" |

## Tests

| Command | Result (summary line) |
|---|---|
| `calc_cli`, `trace_cli`, tests of `lohuwika-trace` | `12 passed`, `18 passed`, all pass |
| outputs before and after: 862 calls of `calc`, 20 calls of `trace` with `--html` | byte-identical |
| CI on `daf9f3d` (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 1904 passed 0 failed 16 ignored |

## Test changes

None: no test merged or removed, no expected value, limit or skip changed.

## Not verified, open points

- Skipped files, for the next cleanup: `crates/lohuwika-layout/`, cli `src/trace_cmd.rs`,
  `tests/trace_cli.rs`, `src/cache.rs`, `tests/cache.rs`. Open finding: C1 of the report.
