# 249 - Summary

- Result: the trace shortens the home path before a full stop too: `in /home/al.` gives `in ~.`.
  `/home/al.old` stays.
- Merged into: dev
- Version impact: patch
- Last complete progress: commit `f75b611`, `tickets/249-trace-home-full-stop/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | `/home/al.-` stays | `-` can be part of a file name |

## Tests

| Command | Result (summary line) |
|---|---|
| `home_before_a_full_stop_is_shortened` | passes, fails before the fix |
| `cargo test --release -p lohuwika-trace`, `trace_cli` | all pass, `19 passed` |
| `HOME=/home/alx lohuwika --trace <dir> run /home/alx.` | no `/home/alx` in the trace |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 1944 passed 0 failed 16 ignored |

## Test changes

None: one new test.
