# 250 - Summary

- Result: review of 249, 060, 111, 082, 070, 195, 199, 202, 071, 217. 12 findings: 8 fixed, 1 bug
  (new ticket [251](../../251-html-report-folder/rd.md)), 1 open (locked file), 2 kept. Report:
  [docs/reviews](../../../docs/reviews/2026-12-22-250-cleanup.md)
- Merged into: dev
- Version impact: none
- Last complete progress: commit `f3995f6`, `tickets/250-cleanup/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | Started before 071, 202 and 217 were on `dev`, on a merge of their branches | same code, no waiting |
| 2026-12-22 | Entries that stood twice in `CHANGELOG.md` removed | left over from merges, same text |

## Tests

| Command | Result (summary line) |
|---|---|
| outputs before and after: 184 `run` of 46 netlists, plain, `--record checks`, `--record none`, `--report html` | identical without date and times |
| tests of `lohuwika-cli` and `lohuwika-spice` | all passed |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2091 passed 0 failed 16 ignored |

Benchmark: in the report.

## Test changes

None: no test merged or removed, no expected value, limit or skip changed.

## Not verified, open points

- Review by the author of the tickets, no independent one.
- Skipped files, for the next cleanup: cli `src/cache.rs`, `tests/cache.rs`, `src/table_file.rs`
  (226, 227).
