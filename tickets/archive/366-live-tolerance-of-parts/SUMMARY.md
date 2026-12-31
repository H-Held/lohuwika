# 366 - Summary

- Result: `lohuwika live --mc --library` takes `.tol` of library part parameters, as `run --mc` does. Warnings about the netlist come once at the start.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `a8d3489f`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the library is still read for every state of the board, the docs now say so | reading it once needs a change of `step_cmd.rs`, locked by 200 |

## Tests

Both new tests failed on the old code: `t366_tolerance_of_a_part_parameter` (E1062), `t366_warnings_of_the_import` (no warning).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `a8d3489f` (Linux, local) | 4427 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI [52870620210](https://github.com/H-Held/lohuwika/actions/runs/52870620210) at `a8d3489f` | Linux, Windows, cargo deny: success |

## Test changes

None.
