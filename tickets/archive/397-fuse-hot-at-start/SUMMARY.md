# 397 - Summary

- Result: a fuse at or above `t_melt` at the start is blown at t = 0, at every current. The time step is never 0 or negative.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `37d6357e`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the blow at the end of a step is a function, called once more before the first step | same rows, images and order as for every other blow |
| 2026-12-31 | the text `no time step fits the fuses` stays and is in the error table | it can still appear when 60 attempts are not enough |

## Tests

C1 with 419.5, 419.76, 450 and 500 °C, 80 A and 0.001 A, and the whole report at 450 °C; C2 with the pads of one fuse held at 450 °C; C3 at 419.4 °C; C4 for `advance` alone. C1, C2 and C4 fail with the old code.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `37d6357e` (Linux, local; one batch with 393 to 397) | 4639 passed, 4 failed (the 4 tests of `lohuwika-layout --test field` that need a browser; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 53012620778 at `37d6357e` | Linux, Windows, cargo deny: success |

## Test changes

None.
