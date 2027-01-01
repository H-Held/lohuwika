# 369 - Summary

- Result: `import asc` copies `.hb`, `K` lines with two inductors and `F` lines. `.dc` with `list`, `dec` or `oct` becomes a comment with a warning.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `a8d3489f`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | a coupling of 1 stays a comment | R2; what should happen with it is a [question to Henry](../../../decisions/open/2026-12-31-369-coupling-of-one.md) |
| 2026-12-31 | a factor `{expression}` stays | the check at the end of the import warns when `run` refuses it |
| 2026-12-31 | `F` with `POLY` and `K` with three inductors stay comments | `run` refuses them |

## Tests

Four new tests in `import_asc.rs` and one unit test failed on the old code.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `a8d3489f` (Linux, local) | 4427 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI [52870620210](https://github.com/H-Held/lohuwika/actions/runs/52870620210) at `a8d3489f` | Linux, Windows, cargo deny: success |

## Test changes

TC-369-1: `import_of_a_schematic_keeps_the_line_as_a_comment` held the old behaviour, see [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).
