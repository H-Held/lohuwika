# 383 - Summary

- Result: 102, 380, 381, 108, 328, 382 reviewed. 5 findings fixed, 4 kept with a reason. No behaviour change. Boards with pairs route about twice as fast.
- Merged into: dev. Version impact: none.
- Findings, reasons, benchmark: [report](../../../docs/reviews/2026-12-31-383-cleanup.md).
- Last complete progress: commit `2d87202c`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the bugs of 108 were fixed in 108, not here | the second review ran before its merge |
| 2026-12-31 | better estimate in the pair search, although two ways of the same cost could change places | 20 runs give the same bytes |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `2d87202c` (Linux, local) | 4574 passed; 4 failed; 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52908171044 at `2d87202c` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

## Test changes

None. No test was merged, removed or changed.

## Skipped files

As in the report of 374. No other ticket is locked by someone else.
