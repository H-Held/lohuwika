# 372 - Summary

- Result: `layout dc` and `layout coil` take 1.6 mm for a board thickness that is not above 0. The count of images and states of `layout thermal` cannot wrap.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `289805b5`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | `layout stray` and `peec` keep their line | `stray` is not in the ticket, `peec` is locked by 080 |

## Tests

(a) gave E0902 with NaN on the old code. (b) was only read: the call of the goal (`--png-every 1e-30`, default `dt`) already gave E0903. With `dt = 1e-30` in the config it is real: a debug build stopped with an overflow, a release build wrapped to 0.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `289805b5` (Linux, local) | 4431 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI [52872682220](https://github.com/H-Held/lohuwika/actions/runs/52872682220) at `289805b5` | Linux, Windows, cargo deny: success |

## Test changes

None.
