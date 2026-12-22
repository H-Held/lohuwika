# 075 - Summary

- Result: `lohuwika trace stats|compare --html <file>` writes the report as one HTML page.
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `e5949ae`, `tickets/075-trace-html-report/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | `--html` writes in addition, standard output stays | exit code and pipes work as before |
| 2026-12-22 | the time bar shows the median per call | the JSON answer has no other time (R1: same numbers) |
| 2026-12-22 | trace files appear without their folder | the page is made to be shared |
| 2026-12-22 | page not writable: exit 1, no report on standard output | the user asked for a file and did not get it |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-trace` | 37 passed; 0 failed |
| `cargo test -p lohuwika-cli --test trace_cli` | 18 passed; 0 failed |
| CI on the last commit (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1868 passed 0 failed 16 ignored |

eval.md: C1 to C8 pass.

## Test changes

None. New tests only.

## Not verified, open points

None.
