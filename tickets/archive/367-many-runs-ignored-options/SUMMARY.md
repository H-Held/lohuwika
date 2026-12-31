# 367 - Summary

- Result: `run` with `--mc`, `--wc` or `.step` refuses `--ac-format`, `--noise-detail` and `--strict` (exit 2). Before, they did nothing.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `a8d3489f`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | `--strict` is refused, not implemented (R2) | no command reports links by itself yet, and `step_cmd.rs` is locked by 200 |

## Tests

`t367_unused_options_are_refused` failed on the old code. The finding about `--strict` was only read before: the option never reached the code of many runs.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `a8d3489f` (Linux, local) | 4427 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI [52870620210](https://github.com/H-Held/lohuwika/actions/runs/52870620210) at `a8d3489f` | Linux, Windows, cargo deny: success |

## Test changes

None.
