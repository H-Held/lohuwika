# 088 - Summary

- Result: the trace record has the last `--detail`, the command that ran, and the bytes written to standard output. Code: `crates/lohuwika-cli/src/trace_cmd.rs`.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `fefee7a`, `tickets/088-trace-cli-record-fields/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | refused option in the place of the command: `usage`; unknown command: its name (as before) | `rd.md`, assumed |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --lib --test trace_cli --test layout_cli` | 58, 9, 16 passed; 0 failed |
| new tests with the old functions | all 3 fail |
| CI on `fefee7a` (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1907 passed 0 failed 16 ignored |

eval.md: C1 to C5 pass.

## Test changes

None. New tests only.

## Not verified, open points

None.
