# 371 - Summary

- Result: A fuse whose parameters are a choice or a text is refused (E0005). `.stim` reads tables of `layout thermal --csv` with a comma in a pad number.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `a8d3489f`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the check covers all six parameters of `[fuse]` | same reason as `rating_a` |
| 2026-12-31 | a column with a comma stands in quotes: `col="T(U1.1,2)"` | `.stim` splits at commas |

## Tests

Both findings were only read before. Both are real: `libcheck` took the part with exit 0, and every column of the table gave E0262.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `a8d3489f` (Linux, local) | 4427 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI [52870620210](https://github.com/H-Held/lohuwika/actions/runs/52870620210) at `a8d3489f` | Linux, Windows, cargo deny: success |

## Test changes

None.
